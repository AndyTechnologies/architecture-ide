# F0.2 — Streaming protocol (`WatchIndexingSession`)

- **Phase:** F0.2 (design review; documentation only)
- **Refactor baseline:** `main` = `origin/main` = `33bb4eb`, Phase 1 **merged**;
  branch `refactor/layered-grpc`. Rust content is byte-identical to the old branch
  tip `59be556`.
- **Worktree:** tracked files clean; only the F0.2 documents are untracked
- **Status:** Proposed. Written in F0.2, before any `.proto` existed; §2 now describes
  the envelope implemented in F5a (log entry L30). Still no server.
- **Related:** RFC-001 §7, ADR-032 (gRPC transport), ADR-034 (local server security), `ERROR-BOUNDARIES.md`, `proto/architecture/v1/indexing.proto`

## 1. Scope

`WatchIndexingSession` is the only streaming RPC in the contract, and it is
**server streaming only**. Client-streaming and bidirectional streaming are not a
requirement anywhere (binding constraint). Indexing itself is not a stream
upload: the client starts a session with a unary call and observes it with this
stream.

## 2. Event envelope

The envelope is the one implemented in `proto/architecture/v1/indexing.proto`
(F5a), and that file is the contract. One event carries a position, the instant at
which it was produced, and exactly one of **four** payloads:

```text
message IndexingEvent {
  uint64 sequence = 1;                      // 1-based, strictly increasing, gap-free per session
  google.protobuf.Timestamp emitted_at = 2;  // server instant; informative, never an ordering fact
  oneof payload {
    SessionSnapshot snapshot = 3; // full state; replaces client state
    SessionDelta    delta    = 4; // incremental status/progress change; mutates
    WarningBatch    warnings = 5; // warnings to add and remove; mutates
    SessionTerminal terminal = 6; // the session became terminal; ends the stream
  }
}

message SessionSnapshot {
  string           session_id  = 1;
  uint64           sequence    = 2; // equals IndexingEvent.sequence
  IndexingStatus   status      = 3;
  IndexingProgress progress    = 4; // projection of the domain progress value
  repeated Warning warnings    = 5; // the complete list, ordered by warning identity
  optional string  snapshot_id = 6; // absent until published
  bool             terminal    = 7; // the captured state is terminal
}

message SessionDelta {
  uint64            sequence    = 1;
  optional IndexingStatus status = 2; // present only when it changed
  IndexingProgress  progress    = 3;
  optional string   snapshot_id = 4; // present only when a snapshot was just published
}

message WarningBatch {
  uint64           sequence = 1;
  repeated Warning added    = 2;
  repeated string  removed  = 3; // identities of the warnings to drop
}

message SessionTerminal {
  uint64           sequence    = 1;
  IndexingStatus   status      = 2; // completed, cancelled or failed
  optional string  snapshot_id = 3; // absent for a cancelled or failed run
}

message WatchIndexingSessionRequest {
  string session_id    = 1;
  uint64 from_sequence = 2; // 0 = "no sequence": send the current snapshot
}
```

Rules for the envelope:

- One event carries **exactly one** payload. A snapshot is never sent together
  with another payload, a delta never restates the whole warning list, and the end
  of a session is never inferred from a delta.
- A snapshot **replaces** client state; a delta and a warning batch **mutate** it;
  a terminal payload **ends** it and is always the last payload a live
  subscription receives.
- Every event carries the sequence, including snapshots. The sequence on a
  snapshot is the sequence assigned at capture time, not a fresh one.
- Every event also carries `emitted_at`, the server instant at which it was
  produced. It is informative only: `sequence` is the sole ordering fact, because
  the domain holds no clock and the transport boundary supplies the instant.
- The `progress` projection mirrors the existing domain progress value; the exact
  field set is fixed by F5 against the current domain type, not invented here.

### Supersession: the two-member sketch

This section originally sketched a **two-member** oneof, whose delta also carried
the warning additions and removals and the terminal flag. It is kept here so the
change is auditable:

```text
oneof payload {
  SessionSnapshot snapshot = 2; // full state; replaces client state
  SessionDelta    delta    = 3; // incremental change, carrying
                                // warnings_added / warnings_removed / terminal
}
```

That sketch was **replaced by the four-member envelope during F5a** (recorded in
log entry L29 of `odd/tasks/refactor-grpc-and-layering.md`; the reconciliation is
L30). The four payload members are adopted for three reasons:

1. **The terminal state is a lifecycle event that ends the stream.** A consumer
   must be able to match on it directly instead of digging for it inside a delta,
   so it is the `SessionTerminal` payload.
2. **Warnings are produced in batches per pipeline step, not incrementally.** A
   warning batch is therefore its own payload (`WarningBatch`) rather than a field
   pair on a progress delta.
3. **Every event carrying its own instant makes replay and the lagged-resync path
   easier to reason about**, which is why `emitted_at` sits on the envelope beside
   `sequence` instead of being implied by arrival order.

The two-member sketch was a **shape, not a requirement**, and it was written
before the envelope had to carry four distinct payload kinds. No invariant below
depends on it: §3–§12 are stated over sequences, snapshots, the replay ring, the
per-subscriber channel and the terminal event, none of which changed.

## 3. Sequence rules

1. Sequences start at **1** for every session.
2. They are **strictly increasing** and **gap-free** within a session. There is no
   sequence reuse, no batch sequence and no per-subscriber sequence.
3. **0 is reserved** as "no sequence" in requests and never appears on an event.
4. A session that is retried is a **new session with a new id and its own
   sequence starting at 1**. Sequences are never continued across sessions.
5. Sequence assignment happens while the state lock is held, so the sequence and
   the state it describes are consistent by construction.
6. The final (terminal) event consumes the next sequence like any other event.

## 4. Snapshot semantics

- A snapshot is the **full session state**: status, progress, the complete warning
  list, current `snapshot_id` (if published) and the terminal flag.
- It is **idempotent**: applying the same snapshot twice yields the same client
  state; applying it after any number of deltas resets the client to the server
  truth.
- The first message on every new subscription is a snapshot. Deltas may only
  follow a snapshot the subscriber has accepted.

## 5. Atomicity: there is no read/subscribe race

The classic defect is: read state → release lock → register subscriber → an event
is published in between → the subscriber never sees it. This protocol removes the
window instead of compensating for it.

Server algorithm, in order, inside **one** critical section:

1. Acquire the session state lock.
2. Read the current state and the current `last_sequence`.
3. Assign the snapshot `sequence = last_sequence`.
4. Register the subscriber with `next_expected = sequence + 1`.
5. Release the lock.
6. Send the snapshot as the first message on the stream.

Any event published after step 5 has a sequence greater than or equal to
`sequence + 1`, so it passes the subscriber's `next_expected` filter and enters the
channel. An event published before step 1 is already reflected in the state read at
step 2. There is therefore no interleaving in which an event is both published and
invisible to the new subscriber.

The ring buffer is **not** part of this argument: it exists only for reconnect
replay. If it were used to paper over a read/subscribe window, the window would
still exist.

## 6. Replay rules

`last` = the newest assigned sequence for that session; the ring buffer holds the
last **256** events, i.e. sequences `[max(1, last - 255), last]`.

| `from_sequence` | Condition | Server response |
| --- | --- | --- |
| `0` | always | snapshot only (current state) |
| `1 .. last-255` | in range but **outside** the buffer | snapshot only |
| `max(1, last-255) .. last` | **within** the buffer and contiguous | snapshot, then deltas for `from ..= last` |
| `last + 1` | attach point | attach with **no replay** (no snapshot? see rule below) |
| `> last + 1` | beyond the session | `INVALID_ARGUMENT` |

Notes:

- Contiguity inside the buffer is guaranteed by construction: the buffer is a ring
  of consecutive sequences, so every sequence in the retained window exists. There
  is no "hole inside the buffer" case.
- `from = last + 1` is the steady-state reconnect: the client already has state up
  to `last`, so the server sends no snapshot and simply registers the subscriber.
  This is the only case where the first message is not a snapshot; the client must
  treat "no snapshot" as "keep my state".
- `from > last + 1` cannot be satisfied without inventing state, so it is a client
  error.
- After a terminal event, replay is still served from the record while it lives
  (§8), and `from = last + 1` attaches to a stream that will produce nothing more.

## 7. Buffers, backpressure and lagged resync

| Buffer | Size | Behaviour |
| --- | --- | --- |
| Session ring buffer (replay) | 256 events | overwrites oldest; used only for replay |
| Per-subscriber channel | 128 events | overflow triggers the lagged path |

Lagged path, per subscriber:

1. If the subscriber's channel is full when an event arrives, the **deltas are
   dropped** for that subscriber (the session state is unaffected).
2. The subscriber is marked **lagged**.
3. It receives **one resync snapshot** carrying the current state and the current
   sequence — not the dropped deltas.
4. If it still does not drain after the resync, the stream is closed with
   `RESOURCE_EXHAUSTED`.
5. The pipeline **never** blocks on a slow observer: indexing, publication and
   other subscribers are independent of one subscriber's consumption rate.

A resync snapshot moves the subscriber's `next_expected` to the snapshot sequence
plus one, exactly like the initial snapshot, so no delta can arrive twice or be
skipped afterwards.

## 8. Terminal retention

- A terminal event (completed, failed or cancelled status) is published as its own
  `SessionTerminal` payload with its own sequence, not as a flag on a delta.
- The in-memory session record, including the ring buffer and terminal event, is
  retained while the session record lives. F0.2 does not define an eviction policy;
  it defines that **no terminal event is dropped while the record exists**.
- Subscribing **after** terminal returns the terminal snapshot and then ends the
  stream. It does **not** reopen, restart or extend the session.
- Restarting work is `RetryIndexing`, which creates a **new** session. Reconnect
  is not retry.
- A cancelled session is terminal: reconnecting shows the cancelled state.

## 9. Cancellation versus disconnection

- **Disconnecting the stream cancels the subscription, not the work.** Dropping
  the observer must not fire the cancellation token, must not change session
  status and must not stop indexing.
- **Only `CancelIndexing` fires the cancellation token.** Cancellation is
  cooperative: the coordinator observes the token between batches and before
  publication (existing Phase 1 behaviour), and a cancelled run publishes no
  snapshot id.
- Both directions require a test: (a) disconnect the stream → indexing still
  finishes; (b) call `CancelIndexing` → the session reaches a terminal cancelled
  state even with no observers connected.
- Closing the stream because of `RESOURCE_EXHAUSTED` (§7) is a transport-level
  close: it must not cancel the work either.

## 10. Duplicates and client bookkeeping

- The server never sends the same sequence twice to one subscriber; the snapshot
  and `next_expected` filter make that structural.
- The client keeps `lastSeenSeq` per session, **discards** any event whose sequence
  is less than or equal to `lastSeenSeq`, and reconnects with
  `from_sequence = lastSeenSeq + 1`.
- On a client-side gap (sequence jump), the client does not attempt to patch: it
  reconnects with `from_sequence = 0` (snapshot-only) or with its own `lastSeenSeq`
  if it still has a contiguous predecessor.
- A snapshot always wins over local state, resetting `lastSeenSeq` to the snapshot
  sequence.

## 11. Limits

- Maximum in-flight events per subscriber: 128 (the channel).
- Maximum replay events per session: 256.
- No client-streaming and no bidirectional streaming.
- A stream for an unknown session id returns `NOT_FOUND` before any message.
- A stream for a session the caller cannot observe (wrong workspace binding, once
  workspace-scoped handles exist) returns `PERMISSION_DENIED` before any message;
  the final authorisation rule is fixed in F6.

## 12. Mandatory streaming tests

Each row is required before F6 can be considered done. Level B in the RFC.

| # | Test | Expected observation |
| --- | --- | --- |
| ST-1 | Disconnect while the snapshot is generated | work continues; a later subscriber sees the same session state; no cancellation |
| ST-2 | Reconnect during progress | snapshot then contiguous deltas; no duplicate sequence |
| ST-3 | Reconnect after terminal | terminal snapshot, then end of stream; session not reopened |
| ST-4 | Buffer saturated (more than 256 events) | old replay becomes snapshot-only; live delivery unaffected |
| ST-5 | Two clients on one session | both receive the same sequences; a lagged one resyncs without disturbing the other |
| ST-6 | Two sessions in different workspaces | sequences are independent; no cross-delivery |
| ST-7 | Observer that does not drain | indexing still finishes; observer gets one resync then `RESOURCE_EXHAUSTED` |
| ST-8 | Out-of-range `from_sequence` | `INVALID_ARGUMENT`; no message emitted |
| ST-9 | Disconnect vs cancel | disconnect leaves status unchanged; `CancelIndexing` reaches cancelled terminal with zero observers |
| ST-10 | Duplicate delivery to the client | client discards sequences `<= lastSeenSeq`; state unchanged |

## 13. Open items

- Exact `Progress` and `WarningDto` field sets are fixed by F5 from the existing
  domain types; this document does not invent field names.
- Session-record eviction is deferred; §8 only constrains retention while the
  record lives.
- The single-listener question (D6) is orthogonal: it affects the HTTP layer, not
  the protocol above.
