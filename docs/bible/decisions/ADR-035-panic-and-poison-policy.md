# ADR-035 — Panic and poison policy

- **Status:** Proposed — draft for signature (2026-12-14). The evidence in this record is
  measured; the acceptance is the owner's act, and the profile line is unchanged until it
  is signed.
- **Date:** 2026-12-14
- **Decision owners:** architecture-ide maintainers
- **Related docs:** `docs/rfc/f0.2/ERROR-BOUNDARIES.md` (§5, §5.1),
  `docs/rfc/RFC-001-refactor-grpc.md` (H18), `odd/tasks/f11-f12-hardening.md` (S2, T2),
  `docs/bible/DECISIONS.md`

## Context

The release profile carries `panic = "abort"` at line 92 of the root manifest, and until
this record it was a line rather than a decision: H18 of RFC-001 calls the policy
"deferred" over a poisoned lock, `ERROR-BOUNDARIES.md` §5 defers it to F11, and no
document states what the setting buys, what it costs or how it squares with the standing
contract that poisoning is a typed error and not a process abort.

Four facts changed the shape of the question since H18 was written.

1. **The 22 unwraps H18 measured are gone.** Issue #30 H4 (T1) converted the last 23
   release-compiled `RwLock` acquisitions whose failure was a panic — 18 in
   `crates/architecture-infrastructure/src/indexing_coordinator.rs`, 5 in
   `crates/architecture-application/src/application.rs` — to typed values, measured 0
   after (`docs/rfc/f0.2/ERROR-BOUNDARIES.md` §5.1). No production lock acquisition turns
   a poison into a panic any more, so the specific failure H18 described no longer
   exists under either policy.
2. **The IPC surface H18 was written against was retired.** F9 deleted every
   `#[tauri::command]`; the engine is reached over the local gRPC server, whose `serve`
   future the host spawns as one task on Tauri's runtime
   (`apps/desktop/src-tauri/src/bootstrap.rs:414@sha256:95e97cf1080bc2d7`). A "panic inside a Tauri command" is a
   shape this process no longer has.
3. **Poison is a typed value in three crates** — `AppError::PoisonedLock`
   (`crates/architecture-infrastructure/src/error.rs:50@sha256:9838b58702427b44`),
   `ApplicationError::Poisoned` (`crates/architecture-application/src/error.rs:46@sha256:8123490032aeaadb`) and
   `WatchError::Poisoned`/`WatchPoll::Poisoned`/`SessionEvent::Poisoned`
   (`crates/architecture-application/src/session_event.rs:231@sha256:8123490032aeaadb`) — each mapped to
   `INTERNAL`, with `into_inner()` and `unwrap_or*` refused as recoveries.
4. **Nothing in the tree reacts to the policy.**
   `grep -rn 'cfg(panic' crates/*/src apps/desktop/src-tauri/src` is empty, and the five
   `catch_unwind` call sites in the workspace are all inside `#[cfg(test)]` modules. There
   is no production panic hook, no supervisor, no restart path and no user-facing
   "engine failed" state.

A poison is only ever produced by a thread that panics while holding the guard. So the
two halves of the question are one question: either the process survives the panic and
meets the typed poison, or it does not survive to read it. This record answers which, and
what each costs.

## Decision

**Keep `panic = "abort"` in `[profile.release]`, and keep poisoning a typed value.** The
code refuses to recover from a poisoned lock and refuses to panic on one; the profile
refuses to continue after a panic. `unwind` buys a process that survives a panic and
nobody that can use it: the only catcher it would enable is the server task, whose death
this host records as a clean drain, so the observable difference is between an application
that disappears and an application that stays up with a dead engine.

Under `abort`:

1. There is **no** `catch_unwind` and **no** unwind-based recovery in production code, and
   none may be added: a proposal to recover from a panic reopens this ADR instead of
   editing a profile in silence.
2. A poison that arrives without a process abort — a panic in a `#[cfg(test)]` build, or
   any future change to this policy — is still reported as the typed value S1 fixes,
   mapped to `INTERNAL`. `unwrap_or_else(|e| e.into_inner())` stays forbidden, because the
   state a panicking thread leaves behind is half-written whether the process survived or
   not.
3. A panic in the shipped binary terminates the process with `SIGABRT`. That is the
   intended terminal state, and the one thing that follows from it is that the policy
   cannot be observed by a test: `cargo test` unwinds regardless of `[profile.release]`
   (E4).

The setting stays at `Cargo.toml:92` and the manifest is not edited by this record. Signing
it changes a document, not a binary.

## Evidence

All five measurements below were taken on branch `feat/30-hardening-f11-f12` at commit
`161f82e`, on the host described in E3. Nothing here is carried from an earlier document.

### E1. The manifest fact, measured

`[profile.release]` is lines 88–93 of the root manifest — five settings — and the policy
is line 92:

```
[profile.release]
codegen-units = 1
lto = true
opt-level = 3
panic = "abort"
strip = true
```

The block lives at the workspace root because the comment above it records the move from
the host manifest in slice 1.7: profiles are only honoured at the workspace root, so this
one line governs every crate in the workspace, including the six libraries and the host.

### E2. The number the policy rests on

The policy's safety argument is "production does not panic on a lock". Three measurements
support it, and none of them is a count of lines in a file:

- `python3 scripts/check-locks.py` → `77 file(s) scanned, 8 lock acquisition(s) and 1
  condvar wait(s) inspected, 0 findings`, exit 0. The gate reads tokens, follows an
  acquisition's own expression chain across lines, and excludes test scaffolding by
  attribute rather than by path.
- S1's classification of the 56 raw `lock().unwrap()` matches the issue started from:
  **27** in `crates/architecture-application/src/testing.rs` (not release-compiled — the
  `mod testing;` declaration carries `#[cfg(test)]`), **26** in
  `crates/architecture-transport-grpc/tests/support/mod.rs`, **2** in
  `crates/architecture-infrastructure/tests/indexing_passes.rs`, **1** in
  `crates/architecture-infrastructure/src/session_bus.rs` which is a doc-comment sentence
  quoting the grep and not an acquisition. **Production: 0.**
- The `RwLock` shape the gate declares out of scope, closed by hand in T1: **23** sites
  before, **0** after. The second uncovered shape (a guard bound to a variable and
  unwrapped later) was checked the same way and holds 0 sites.

Two further counts, because "0 lock panics" is not "0 panic sites": the token census of
the same release surface (S1's rule, reusing the gate's own `#[cfg(test)]` classifier)
finds **208 panic-site tokens over 81 release-compiled files**, and they split
**192 in `crates/architecture-infrastructure/src/graph/contract_suite.rs`** — the shared
Level A suite, public on purpose (`crates/architecture-infrastructure/src/graph/mod.rs:13@sha256:5f336161be763278`),
whose assertions no production path calls — and **16 in product code**:

| File | Sites | What they assert |
| --- | --- | --- |
| `crates/architecture-infrastructure/src/language/rust.rs` | 7 | a frontend construct carries a symbol kind and evidence, and every kind has a token |
| `crates/architecture-infrastructure/src/language/typescript.rs` | 6 | the same three invariants for the TypeScript frontend |
| `crates/architecture-infrastructure/src/indexing_coordinator.rs` | 1 | the global Rayon pool built once (`:35`) |
| `apps/desktop/src-tauri/src/bootstrap.rs` | 1 | serialising a string as JSON cannot fail (`:140`) |
| `apps/desktop/src-tauri/src/lib.rs` | 1 | the Tauri application builds (`:38`) |

None of the 16 holds a lock, and none is reachable through a `Result`: they are invariant
assertions about the frontends and two startup failures. Under `abort` each of them is a
process exit; under `unwind` each is a poisoned lock or a dead task, since the code that
would hold one either already returned or holds nothing. The census is a token count, so
panic sites that are not a token of this shape — arithmetic overflow, slice indexing — are
not in the 208 and the number is a lower bound, not a total.

### E3. The cost of each branch, measured

The two builds are of the same commit and the same tree, differing only in the value of
line 92. Both were built against a fresh target directory
(`--target x86_64-unknown-linux-gnu`) so that neither measurement reuses the other's
artifacts; the tree was restored to `abort` afterwards, so `Cargo.toml` is byte-identical
to `161f82e` and `git status` shows it unchanged.

| Profile | Elapsed | Binary |
| --- | --- | --- |
| `panic = "abort"` | **302 s** | **11 096 224 B** (10.58 MiB) |
| `panic = "unwind"` | **336 s** | **12 657 792 B** (12.07 MiB) |
| Difference | +34 s (+11.3 %) | +1 561 568 B (**+14.07 %**) |

A second pair built in the default target directory reproduces it within 1 kB: 11 097 152 B
against 12 657 760 B, +14.06 %, with the `unwind` rebuild taking 346 s from a warm `abort`
cache. The delta is not debug information — `strip = true` — and the section table says
where it is: `.gcc_except_table` 6 644 → 370 568 B, `.eh_frame` 454 152 → 589 120 B,
`.eh_frame_hdr` 61 164 → 73 492 B, `.text` 6 499 530 → 7 541 322 B. Unwind landing pads and
their tables, all of it paid to unwind into a process that has nothing to catch the unwind.

Host: 20 logical cores, `rustc 1.98.0 (88d9e12ae 2026-08-18)`, `cargo 1.98.0
(797e8a9bc 2026-08-05)`. Two setting values on one machine are a ratio, not a benchmark;
the absolute seconds will not reproduce elsewhere and the ratio is what is claimed.

### E4. What a panic does under each policy, observed

Measured, not reasoned. A throw-away crate outside the tree copies the workspace's release
profile — same `lto`, `codegen-units`, `opt-level`, `strip` — and panics in four places:
a thread that holds a mutex guard, the main thread, a Tokio task, and an `extern "C"`
callback of the kind GTK invokes. Its source is in `## Verification` below so the
observation is reproducible, and its two binaries were built from the same source.

| Panic in | `panic = "abort"` | `panic = "unwind"` |
| --- | --- | --- |
| a thread holding a guard | process gone, exit 134; no join result, no poison readable | thread joins as `Err`, lock **poisoned and readable**, process alive, exit 0 |
| the main thread | process gone, exit 134; **no destructor ran** | destructors ran, then exit 101 |
| a Tokio task | process gone, exit 134 | task joins as `Err`, process alive, exit 0 |
| an `extern "C"` callback | process gone, exit 134 | `thread caused non-unwinding panic. aborting.`, exit **134** |

Two of those rows decide the question.

**The Tokio row is where `unwind` looks best and is worth least in this host.** The server
is one spawned task (`apps/desktop/src-tauri/src/bootstrap.rs:414@sha256:95e97cf1080bc2d7`). Its `JoinHandle` is
kept for shutdown and never awaited for a result, and the drain path matches
`Err(RecvTimeoutError::Disconnected)` together with `Ok(())` as `Drained`
(`apps/desktop/src-tauri/src/bootstrap.rs:454@sha256:16c59140b71e8019`). A panicking `serve` future drops its
captured sender, so the exit path reports **a clean drain** over a task that died of a
panic. The measured `unwind` outcome — task gone, process alive, exit 0 — is exactly this
host's behaviour: a window that still opens, a server that no longer answers, and a
shutdown that reports success. Under `abort` the same panic is a `SIGABRT` and a restart.

**The `extern "C"` row is where `unwind` does not apply.** A panic that leaves a callback
crossing the C ABI aborts the process under either policy, because the unwind cannot pass
through C. Tauri's window and event callbacks are exactly that shape, so the main-thread
half of "what happens under `unwind`" is decided by the ABI, not by the profile.

The probe also pins the limit of the test suite: with `[profile.release] panic = "abort"`
in force, `cargo test --release` still unwinds — a test that panics a thread holding a
mutex and then reads the poison passes. The typed-poison contract (S1) is therefore
exercised by the 28 + 199 + 83 + 16 tests T1 left green across the four crates, in a suite
that no shipped binary can run, and no test in this workspace can observe the abort that
binary ships with.

## Alternatives considered

**`panic = "unwind"` with no other change.** The alternative the decision rejects. It buys
a live process after a panic and a poison the code can read, at +14.07 % binary size and
+11.3 % build time, and it delivers the poison to a caller that, in this host, reports the
dead task as a drained server and offers the user no way to recover. A process that
survives a panic and cannot serve is a worse failure than a process that stops.

**`unwind` plus `catch_unwind` at the task boundary.** Rejected for the same reason
`ERROR-BOUNDARIES.md` §5 rejected it before the policy was decided: it does not bring a
panicking session back, it hides where the panic was, and it would add the one thing that
makes a half-written in-memory state look usable.

**`abort` plus a panic hook.** The one alternative that is *compatible* with this decision
and not yet in the tree: `std::panic::set_hook` runs before the abort, so a hook could log
the payload and the thread. It is a code change with a product consequence (where the log
goes, whether it survives the process), it is outside this record's edit surface, and it
does not change the policy. It is listed as follow-up work rather than decided here.

**Abort in the binary and unwind in the libraries.** Not a choice Cargo offers: the panic
strategy is a property of the linked artefact, and one workspace builds one host binary.

## Consequences

**The typed poison and the abort policy are consistent, and the record should say how.**
`ERROR-BOUNDARIES.md` §5's contract is about what the code does when it observes a poisoned
lock: it reports a typed error and maps it to `INTERNAL`. It never said the process must
survive long enough to observe one, and it forbids the two things that would make surviving
safe in the wrong way — panicking on a lock and silently recovering from poison. Under
`abort` and a panic, the lock's poison branches are unreachable in the shipped binary,
because the process is gone at the panic. That is not dead code by accident: it is the
contract's shape, tested under the unwind profile, and it is what a future change to this
policy inherits. A reader who finds a `Result<_, Poisoned>` that production cannot reach
should read it as a decided interface, not as a missed simplification.

**The cost of a panic under this policy.** Any panic in the shipped binary terminates the
application: 16 possible sites over invariant assertions and two startup failures, plus
whatever arithmetic and indexing panics the census cannot see. There is no crash reporting,
no save-on-panic and no restart supervisor; the engine's own artefacts are verified before
publication (`docs/bible/DECISIONS.md`, ADR-012), so the durable state is not left
half-published by a kill, and the in-memory state a panicking thread would have left
half-written is not inherited by anything because the process ends.

**The policy is invisible to the test suite.** Every poison test this repository owns runs
under `unwind`; nothing tests what the binary does with `SIGABRT`. Changing the profile is
therefore a delivery-surface change with no failing test to warn about it — which is why
this ADR, rather than a code comment, is the place a future change has to argue with.

**Platform limits of these numbers.** The sizes and times are Linux/x86-64 only (E3). The
behavioural rows are ABI and runtime facts and do not depend on the platform, except for the
`SIGABRT` exit code, which is 134 here and differs on Windows.

## Verification

Every command below was run on the tree at `161f82e`; the outputs are pasted as observed.

The gate H4's rule rests on (E2):

```
$ python3 scripts/check-locks.py
check-locks: OK — 77 file(s) scanned, 8 lock acquisition(s) and 1 condvar wait(s) inspected, 0 findings
$ echo $?
0
```

The manifest fact (E1):

```
$ grep -n 'panic\|\[profile' Cargo.toml
88:[profile.release]
92:panic = "abort"
$ wc -l Cargo.toml
93 Cargo.toml
```

The panic-site census (E2) — S1's surface, with the gate's own `#[cfg(test)]` classifier:

```bash
python3 - <<'PY'
import importlib.util, pathlib
spec = importlib.util.spec_from_file_location("gate", "scripts/check-locks.py")
gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)
root = pathlib.Path(".")
surface = [p for p in list(root.glob("crates/*/src/**/*.rs"))
           + list(root.glob("apps/desktop/src-tauri/src/**/*.rs")) if p.is_file()]
files = [p for p in surface if p.name != "testing.rs" and not p.name.endswith("_tests.rs")]
per_file = {}
for path in files:
    tokens = gate.strip_cfg_test(gate.tokenize(path.read_text(encoding="utf-8")))
    for i, token in enumerate(tokens):
        prev = tokens[i - 1].text if i else None
        nxt = tokens[i + 1].text if i + 1 < len(tokens) else None
        if token.text in ("unwrap", "unwrap_err", "expect", "expect_err") and prev == "." and nxt == "(":
            per_file[str(path)] = per_file.get(str(path), 0) + 1
        elif token.text in ("panic", "unreachable", "todo", "unimplemented") and nxt == "!":
            per_file[str(path)] = per_file.get(str(path), 0) + 1
for path, count in sorted(per_file.items()):
    print(f"{count:4d}  {path}")
print(f"{len(files)} release-compiled file(s) scanned, {sum(per_file.values())} panic-site token(s)")
PY
```

```
   1  apps/desktop/src-tauri/src/bootstrap.rs
   1  apps/desktop/src-tauri/src/lib.rs
 192  crates/architecture-infrastructure/src/graph/contract_suite.rs
   1  crates/architecture-infrastructure/src/indexing_coordinator.rs
   7  crates/architecture-infrastructure/src/language/rust.rs
   6  crates/architecture-infrastructure/src/language/typescript.rs
81 release-compiled file(s) scanned, 208 panic-site token(s)
```

The two builds of E3, `panic` line edited between them and restored afterwards:

```bash
$ START=$(date +%s); cargo build --release -p architecture-ide --target x86_64-unknown-linux-gnu; END=$(date +%s); echo $((END-START))
    Finished `release` profile [optimized] target(s) in 5m 02s
302
$ stat -c '%s bytes' target/x86_64-unknown-linux-gnu/release/architecture-ide
11096224 bytes

$ sed -i 's/^panic = "abort"$/panic = "unwind"/' Cargo.toml
$ START=$(date +%s); cargo build --release -p architecture-ide --target x86_64-unknown-linux-gnu; END=$(date +%s); echo $((END-START))
    Finished `release` profile [optimized] target(s) in 5m 36s
336
$ stat -c '%s bytes' target/x86_64-unknown-linux-gnu/release/architecture-ide
12657792 bytes

$ sed -i 's/^panic = "unwind"$/panic = "abort"/' Cargo.toml
```

The behaviour of E4, from a crate outside the tree that copies this workspace's
`[profile.release]` and panics in four places:

```rust
use std::sync::{Arc, Mutex};
use std::thread;

struct HalfWritten { a: u32, b: u32 }

fn main() {
    match std::env::args().nth(1).unwrap_or_default().as_str() {
        "thread" => {
            let state = Arc::new(Mutex::new(HalfWritten { a: 0, b: 0 }));
            let shared = Arc::clone(&state);
            let handle = thread::spawn(move || {
                let mut guard = shared.lock().unwrap();
                guard.a = 1; // half of the write a session would publish
                panic!("panic while holding the guard");
            });
            println!("[after join] thread result is_err={}", handle.join().is_err());
            println!("[after join] lock poisoned={}", state.lock().is_err());
            println!("[after join] process still alive");
        }
        "main" => {
            let _guard = Guard("main-thread guard");
            panic!("panic on the main thread");
        }
        "tokio" => {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2).build().unwrap();
            runtime.block_on(async {
                let joined = tokio::spawn(async { panic!("panic inside a tokio task") }).await;
                println!("[after await] task result is_err={}", joined.is_err());
                println!("[after await] process still alive");
            });
        }
        "ffi" => {
            extern "C" fn callback() { panic!("panic inside an extern \"C\" callback") }
            call_callback(callback);
        }
        other => panic!("unknown mode {other}"),
    }
}

struct Guard(&'static str);
impl Drop for Guard { fn drop(&mut self) { println!("[drop] {} ran", self.0); } }

fn call_callback(callback: extern "C" fn()) { callback(); }
```

```bash
# panic = "abort" in the probe's [profile.release]
$ cargo build --release --offline && for m in thread main tokio ffi; do ./target/release/panicprobe $m; echo "EXIT=$?"; done
thread '<unnamed>' panicked at src/main.rs:26:9: panic while holding the guard
Aborted (core dumped)          EXIT=134
thread 'main' panicked at src/main.rs:46:5: panic on the main thread
Aborted (core dumped)          EXIT=134
thread 'tokio-rt-worker' panicked at src/main.rs:56:13: panic inside a tokio task
Aborted (core dumped)          EXIT=134
thread 'main' panicked at src/main.rs:65:5: panic inside an extern "C" callback
Aborted (core dumped)          EXIT=134

# panic = "unwind" in the probe's [profile.release]
$ cargo build --release --offline && for m in thread main tokio ffi; do ./target/release/panicprobe $m; echo "EXIT=$?"; done
thread '<unnamed>' panicked at src/main.rs:26:9: panic while holding the guard
[after join] thread result is_err=true
[after join] lock poisoned=true
[after join] process still alive
EXIT=0
thread 'main' panicked at src/main.rs:46:5: panic on the main thread
[drop] main-thread guard ran
EXIT=101
thread 'tokio-rt-worker' panicked at src/main.rs:56:13: panic inside a tokio task
[after await] task result is_err=true
[after await] process still alive
EXIT=0
thread 'main' panicked at src/main.rs:65:5: panic inside an extern "C" callback
thread caused non-unwinding panic. aborting.
Aborted (core dumped)          EXIT=134
```

(The `note: run with RUST_BACKTRACE=1` line each panic prints, and the shell's own
"Aborted (core dumped)" job line with its pid, are omitted from the transcripts above;
nothing else is.)

That `cargo test` cannot see the policy (E4):

```bash
# probe with [profile.release] panic = "abort"
$ cargo test --release --offline
running 1 test
test release_profile_abort_does_not_apply_to_test_targets ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

(The bin target's own `running 0 tests` line is omitted; the integration test is the one
that panics a thread and reads the poison.)

The documentation gates for this record:

```
$ python3 scripts/check-docs.py
check-docs: C1 status parity: 6 ADR file(s) compared, 0 violation(s)
check-docs:   skipped: 29 register row(s) and 7 ADR file(s) below ADR-030 are not compared: the register numbers those rows differently from their files, so status parity is not defined for them (AGENTS.md section 2.3)
check-docs: C2 register integrity: 36 row(s), 13 ADR file(s), 0 violation(s)
check-docs: C3 citations: 299 citation(s) resolved, 276 with a content hash verified, 0 carrying no hash yet, 23 too large to pin, 0 finding(s), 3 marked deliberate citation(s), enforced
check-docs: OK
$ echo $?
0
```

(The three `marked C3` lines, the historical-document skip line and the not-pinned line the
gate also prints are omitted; the counts above are the full summary.)

## Follow-up

- **H18's status line.** RFC-001's H18 row still reads `Open` over `Cargo.toml:79`, a line
  that has not carried the policy since the workspace root moved. It is corrected to point
  at this record and at line 92; the correction lives in `docs/rfc/RFC-001-refactor-grpc.md`,
  which is outside the surfaces this record was written under, so it is owed rather than
  done.
- **A panic hook.** `std::panic::set_hook` runs before the abort (E4 does not measure it;
  it is Rust's documented order) and would turn an otherwise silent `SIGABRT` into a log
  line. It is a code change with a product decision inside it — where the log goes — and it
  does not reopen the policy.
- **The drain report.** `apps/desktop/src-tauri/src/bootstrap.rs:454@sha256:16c59140b71e8019` treats a panicking
  server task as `Drained`. Under `abort` that branch is unreachable, so it is not a defect
  today; it becomes one the moment this policy changes, which is a second reason the
  reopen rule is written as it is.
- **What would make `unwind` the right answer.** A supervisor that notices the dead engine
  and restarts the transport or tells the user, or a durable in-memory recovery story for
  the coordinator's maps. Neither exists, and a policy is not the place to invent them.
- **This record's status.** `Proposed` until the owner signs it; the register row in
  `docs/bible/DECISIONS.md` carries the same status and moves with it.
